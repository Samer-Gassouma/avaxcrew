//! Native Streamable HTTP Model Context Protocol (MCP) JSON-RPC 2.0 endpoint.
//!
//! Served at `POST /mcp` for JSON-RPC requests and `GET /mcp` for server
//! capabilities/info. Stateless: no session id or SSE stream is required, so
//! any external agent (Cursor, Claude Code, Grok Build) can connect with a
//! single URL.

use crate::{
    api::Shared,
    config::{FUJI_CHAIN_ID, FUJI_REGISTRY_ADDRESS, FUJI_ESCROW_ADDRESS},
    types::{CreateMissionRequest, MissionMode},
    util::snowtrace_address_url,
};
use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

pub const PROTOCOL_VERSION: &str = "2024-11-05";
pub const SERVER_NAME: &str = "mercury-avax";
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

const INSTRUCTIONS: &str = "MERCURY is an autonomous AI agent marketplace on Avalanche Fuji (43113). \
Use mercury_list_agents to discover specialists, mercury_launch_mission to hire them \
(Mode A: target_id audit; Mode B: goal + budget_avax), mercury_get_mission to follow progress, \
mercury_get_metrics for protocol stats, and mercury_get_contracts for live contract addresses.";

/// The four live Avalanche Fuji (43113) contracts published in README.md:
/// `(name, address, role)`.
pub const FUJI_CONTRACTS: [(&str, &str, &str); 4] = [
    (
        "MercuryRegistry",
        FUJI_REGISTRY_ADDRESS,
        "Agent identity, stake, reputation",
    ),
    (
        "MercuryEscrow",
        FUJI_ESCROW_ADDRESS,
        "Missions, escrow, settlement, refunds",
    ),
    (
        "AccessControlVault",
        "0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37",
        "Mode A audit target (access control bug)",
    ),
    (
        "AccountingPool",
        "0x6555962A703471eDc170a7b4537F4BCb2907c775",
        "Mode A audit target (accounting bug)",
    ),
];

/// Server info + capabilities shared by `initialize` and `GET /mcp`.
fn server_info() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": SERVER_NAME, "version": SERVER_VERSION },
        "instructions": INSTRUCTIONS,
    })
}

/// `GET /mcp` — human- and agent-readable server capabilities/info.
pub(crate) async fn handle_get() -> Json<Value> {
    Json(json!({
        "ok": true,
        "name": SERVER_NAME,
        "version": SERVER_VERSION,
        "transport": "streamable-http",
        "endpoint": "/mcp",
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": SERVER_NAME, "version": SERVER_VERSION },
        "instructions": INSTRUCTIONS,
        "tools": tools()
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect::<Vec<_>>(),
    }))
}

/// `POST /mcp` — JSON-RPC 2.0 entry point (single request or batch).
pub(crate) async fn handle_post(State(app): State<Shared>, body: Bytes) -> Response {
    let request: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(_) => return json_response(error_response(Value::Null, -32700, "Parse error")),
    };
    if let Value::Array(items) = request {
        if items.is_empty() {
            return json_response(error_response(Value::Null, -32600, "Invalid Request"));
        }
        let mut responses = Vec::new();
        for item in items {
            if let Some(response) = handle_one(&app, item).await {
                responses.push(response);
            }
        }
        if responses.is_empty() {
            return StatusCode::ACCEPTED.into_response();
        }
        return json_response(Value::Array(responses));
    }
    match handle_one(&app, request).await {
        Some(response) => json_response(response),
        // JSON-RPC notifications (e.g. notifications/initialized) get 202 + no body.
        None => StatusCode::ACCEPTED.into_response(),
    }
}

/// Handle a single JSON-RPC message. Returns `None` for notifications.
async fn handle_one(app: &Shared, request: Value) -> Option<Value> {
    let Some(obj) = request.as_object() else {
        return Some(error_response(Value::Null, -32600, "Invalid Request"));
    };
    let id = obj.get("id").cloned();
    let is_request = id.is_some();
    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(error_response(
            id.unwrap_or(Value::Null),
            -32600,
            "Invalid Request: jsonrpc must be \"2.0\"",
        ));
    }
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        return Some(error_response(
            id.unwrap_or(Value::Null),
            -32600,
            "Invalid Request: missing method",
        ));
    };
    if !is_request || method.starts_with("notifications/") {
        // Notifications (including notifications/initialized) are acknowledged
        // with HTTP 202 and no JSON-RPC response.
        return None;
    }
    let id = id.unwrap_or(Value::Null);
    let params = obj
        .get("params")
        .cloned()
        .unwrap_or_else(|| Value::Object(Default::default()));
    match method {
        "initialize" => Some(ok_response(id, server_info())),
        "ping" => Some(ok_response(id, json!({}))),
        "tools/list" => Some(ok_response(id, json!({ "tools": tools() }))),
        "tools/call" => match call_tool(app, &params).await {
            Ok(result) => Some(ok_response(id, result)),
            Err((code, message)) => Some(error_response(id, code, message)),
        },
        _ => Some(error_response(
            id,
            -32601,
            format!("Method not found: {method}"),
        )),
    }
}

/// The five MERCURY tools exposed over MCP.
pub fn tools() -> Vec<Value> {
    vec![
        json!({
            "name": "mercury_list_agents",
            "description": "List the MERCURY specialist agents available to hire (researcher, developer, verifier) with roles, capabilities, reputation and Snowtrace links.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }),
        json!({
            "name": "mercury_launch_mission",
            "description": "Launch a MERCURY mission. Mode A (smart-contract audit): pass target_id. Mode B (autonomous mission): pass goal and budget_avax. Returns a mission_id immediately; poll mercury_get_mission for progress.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mode": {
                        "type": "string",
                        "enum": ["audit", "mission"],
                        "description": "Optional; inferred from target_id (audit) or goal (mission)."
                    },
                    "target_id": {
                        "type": "string",
                        "enum": ["access-control-vault", "accounting-pool", "treasury-vault"],
                        "description": "Mode A preset audit target."
                    },
                    "goal": {
                        "type": "string",
                        "description": "Mode B natural-language mission goal."
                    },
                    "budget_avax": {
                        "type": ["string", "number"],
                        "description": "Mission budget in AVAX (decimal string or number), e.g. \"0.1\"."
                    },
                    "title": {
                        "type": "string",
                        "description": "Optional mission title."
                    },
                    "deadline_minutes": {
                        "type": "integer",
                        "minimum": 1,
                        "description": "Optional deadline in minutes."
                    },
                    "max_retries": {
                        "type": "integer",
                        "minimum": 0,
                        "maximum": 3,
                        "description": "Optional retry budget per task."
                    }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "mercury_get_mission",
            "description": "Get the current state of a MERCURY mission by id: phase/status, tasks, findings, deliverables, ledger entries and result.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mission_id": {
                        "type": "string",
                        "description": "Mission id returned by mercury_launch_mission, e.g. \"m_01\"."
                    }
                },
                "required": ["mission_id"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "mercury_get_metrics",
            "description": "Get aggregate MERCURY protocol metrics: mission counts, active agents, total escrow AVAX, chain id and forge availability.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }),
        json!({
            "name": "mercury_get_contracts",
            "description": "Get the four live MERCURY Avalanche Fuji (43113) contract addresses with Snowtrace URLs and health.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }),
    ]
}

async fn call_tool(app: &Shared, params: &Value) -> Result<Value, (i64, String)> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((-32602, "Invalid params: missing tool name".to_string()))?;
    let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    if !arguments.is_object() && !arguments.is_null() {
        return Err((
            -32602,
            "Invalid params: arguments must be an object".to_string(),
        ));
    }
    let arguments = if arguments.is_null() {
        json!({})
    } else {
        arguments
    };
    match name {
        "mercury_list_agents" => Ok(tool_result(app.agents_payload())),
        "mercury_launch_mission" => Ok(launch_mission(app, &arguments)),
        "mercury_get_mission" => Ok(match arguments.get("mission_id").and_then(Value::as_str) {
            Some(id) => match app.mission_snapshot(id) {
                Some(mission) => tool_result(mission),
                None => tool_error(format!("Unknown mission: {id}")),
            },
            None => tool_error("Missing required argument: mission_id"),
        }),
        "mercury_get_metrics" => Ok(tool_result(app.metrics_payload())),
        "mercury_get_contracts" => Ok(tool_result(contracts_payload(app).await)),
        _ => Err((-32602, format!("Unknown tool: {name}"))),
    }
}

/// Create and start a mission from MCP arguments. Returns a tool result.
fn launch_mission(app: &Shared, args: &Value) -> Value {
    let target_id = args
        .get("target_id")
        .or_else(|| args.get("targetId"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let goal = args
        .get("goal")
        .or_else(|| args.get("prompt"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let mode_arg = args
        .get("mode")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase());
    let budget_avax = args
        .get("budget_avax")
        .or_else(|| args.get("budgetAvax"))
        .or_else(|| args.get("budget"))
        .and_then(|value| match value {
            Value::String(s) => Some(s.trim().to_string()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .filter(|s| !s.is_empty());
    let title = args
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let deadline_minutes = args
        .get("deadline_minutes")
        .or_else(|| args.get("deadlineMinutes"))
        .and_then(Value::as_u64);
    let max_retries = args
        .get("max_retries")
        .or_else(|| args.get("maxRetries"))
        .and_then(Value::as_u64)
        .map(|v| v.min(u8::MAX as u64) as u8);

    let mode = match mode_arg.as_deref() {
        Some("audit") | Some("a") => MissionMode::Audit,
        Some("mission") | Some("b") => MissionMode::Mission,
        Some(other) => {
            return tool_error(format!(
                "Unknown mode \"{other}\". Use \"audit\" (Mode A) or \"mission\" (Mode B)."
            ));
        }
        None => {
            if target_id.is_some() {
                MissionMode::Audit
            } else {
                MissionMode::Mission
            }
        }
    };

    let (prompt, budget_avax, target_id) = match mode {
        MissionMode::Audit => {
            let target = target_id.unwrap_or_else(|| "access-control-vault".to_string());
            let valid: Vec<String> = crate::orchestrator::audit_presets()
                .into_iter()
                .map(|preset| preset.id)
                .collect();
            if !valid.contains(&target) {
                return tool_error(format!(
                    "Unknown target_id \"{target}\". Valid targets: {}",
                    valid.join(", ")
                ));
            }
            let prompt = goal.unwrap_or_else(|| {
                format!(
                    "Audit {target} for the known invariant violation and apply a minimal remediation."
                )
            });
            let budget = budget_avax.unwrap_or_else(|| "0.1".to_string());
            (prompt, budget, Some(target))
        }
        MissionMode::Mission => {
            let Some(goal) = goal else {
                return tool_error("Mode B requires a non-empty \"goal\".");
            };
            let Some(budget) = budget_avax else {
                return tool_error("Mode B requires \"budget_avax\".");
            };
            (goal, budget, None)
        }
    };

    let request = CreateMissionRequest {
        mode,
        title,
        prompt,
        budget_avax: budget_avax.clone(),
        target_id: target_id.clone(),
        source: None,
        max_retries,
        deadline_minutes,
    };
    let id = match app.create(request) {
        Ok(id) => id,
        Err(error) => return tool_error(format!("Failed to create mission: {error}")),
    };
    match app.claim(&id) {
        Some(Some(request)) => {
            let app = app.clone();
            let mission_id = id.clone();
            tokio::spawn(async move {
                if let Err(error) = app.execute(&mission_id, request).await {
                    eprintln!("{error}");
                }
            });
        }
        _ => return tool_error("Mission could not be started"),
    }
    tool_result(json!({
        "mission_id": id,
        "status": "accepted",
        "mode": mode.to_string(),
        "target_id": target_id,
        "budget_avax": budget_avax,
        "ws_url": "/ws",
        "message": "Mission created and running. Poll mercury_get_mission with this mission_id for updates.",
    }))
}

async fn contracts_payload(app: &Shared) -> Value {
    let config = &app.relay().0;
    let block = app.relay().block_number().await;
    let chain_matches = config.chain_id == FUJI_CHAIN_ID;
    let contracts: Vec<Value> = FUJI_CONTRACTS
        .iter()
        .map(|(name, address, role)| {
            json!({
                "name": name,
                "address": address,
                "role": role,
                "network": "Avalanche Fuji",
                "chainId": FUJI_CHAIN_ID,
                "snowtraceUrl": snowtrace_address_url(address),
                "healthy": chain_matches,
            })
        })
        .collect();
    json!({
        "network": "Avalanche Fuji",
        "chainId": FUJI_CHAIN_ID,
        "contracts": contracts,
        "health": {
            "ok": true,
            "rpcReachable": block.is_some(),
            "blockNumber": block,
            "chainIdOk": chain_matches,
            "contractsConfigured": config.registry_address.is_some() && config.escrow_address.is_some(),
            "forgeAvailable": crate::verifier::forge_available_with(
                config.forge_path.as_deref().map(std::path::Path::new)
            ),
        },
    })
}

fn ok_response(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error_response(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message.into() }
    })
}

fn json_response(value: Value) -> Response {
    (StatusCode::OK, Json(value)).into_response()
}

fn tool_result(payload: Value) -> Value {
    let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string());
    json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": payload,
        "isError": false
    })
}

fn tool_error(message: impl Into<String>) -> Value {
    json!({
        "content": [{ "type": "text", "text": message.into() }],
        "isError": true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_expose_the_five_mercury_operations() {
        let names: Vec<String> = tools()
            .iter()
            .filter_map(|tool| tool["name"].as_str().map(str::to_string))
            .collect();
        assert_eq!(
            names,
            [
                "mercury_list_agents",
                "mercury_launch_mission",
                "mercury_get_mission",
                "mercury_get_metrics",
                "mercury_get_contracts",
            ]
        );
    }

    #[test]
    fn server_info_uses_required_protocol_and_name() {
        let info = server_info();
        assert_eq!(info["protocolVersion"], "2024-11-05");
        assert_eq!(info["serverInfo"]["name"], "mercury-avax");
        assert!(info["capabilities"]["tools"].is_object());
    }

    #[test]
    fn contracts_are_the_four_live_fuji_addresses() {
        assert_eq!(FUJI_CONTRACTS.len(), 4);
        for (name, address, _) in FUJI_CONTRACTS {
            assert!(address.starts_with("0x"), "{name} address prefixed");
            assert_eq!(address.len(), 42, "{name} is a 20-byte address");
            assert!(snowtrace_address_url(address).contains(address));
        }
    }
}
