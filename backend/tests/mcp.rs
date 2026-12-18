use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use mercury::{api, config::Config, relayer::Relayer};
use serde_json::{Value, json};
use tokio::time::{Duration, sleep, timeout};
use tower::ServiceExt;

fn app() -> Router {
    let mut config = Config::load();
    config.force_simulated = true;
    config.llm_provider = "deterministic".into();
    config.bid_delay_ms = 2;
    api::router(Relayer(config))
}

async fn post_mcp(app: &Router, payload: Value) -> (StatusCode, Option<Value>) {
    let response = app
        .clone()
        .oneshot(
            Request::post("/mcp")
                .header("content-type", "application/json")
                .header("accept", "application/json, text/event-stream")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 8_000_000).await.unwrap();
    let body = if bytes.is_empty() {
        None
    } else {
        Some(serde_json::from_slice(&bytes).unwrap())
    };
    (status, body)
}

async fn mcp_call(app: &Router, payload: Value) -> Value {
    let (status, body) = post_mcp(app, payload).await;
    assert_eq!(status, StatusCode::OK);
    body.expect("JSON-RPC response body")
}

fn tool_payload(response: &Value) -> Value {
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["result"]["isError"], false, "tool failed: {response}");
    assert_eq!(response["result"]["content"][0]["type"], "text");
    let text = response["result"]["content"][0]["text"].as_str().unwrap();
    let parsed: Value = serde_json::from_str(text).expect("tool text is valid JSON");
    assert_eq!(parsed, response["result"]["structuredContent"]);
    parsed
}

#[tokio::test]
async fn get_mcp_returns_server_capabilities_and_info() {
    let app = app();
    let response = app
        .clone()
        .oneshot(Request::get("/mcp").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get("content-type").unwrap(),
        "application/json"
    );
    let body: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 65_536).await.unwrap()).unwrap();
    assert_eq!(body["ok"], true);
    assert_eq!(body["endpoint"], "/mcp");
    assert_eq!(body["transport"], "streamable-http");
    assert_eq!(body["protocolVersion"], "2024-11-05");
    assert_eq!(body["serverInfo"]["name"], "mercury-avax");
    assert!(body["capabilities"]["tools"].is_object());
    let tools = body["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 5);
    assert!(tools.iter().any(|t| t == "mercury_list_agents"));
    assert!(tools.iter().any(|t| t == "mercury_get_contracts"));
}

#[tokio::test]
async fn initialize_returns_valid_jsonrpc_mcp_response() {
    let app = app();
    let response = mcp_call(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "test-client", "version": "0.1.0" }
            }
        }),
    )
    .await;
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 1);
    assert_eq!(response["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(response["result"]["serverInfo"]["name"], "mercury-avax");
    assert_eq!(
        response["result"]["capabilities"]["tools"]["listChanged"],
        false
    );
    assert!(response["result"]["instructions"].is_string());

    let (status, body) = post_mcp(
        &app,
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert!(body.is_none(), "notifications must not return a JSON-RPC body");
}

#[tokio::test]
async fn ping_returns_empty_result() {
    let app = app();
    let response = mcp_call(&app, json!({ "jsonrpc": "2.0", "id": "p", "method": "ping" })).await;
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], "p");
    assert_eq!(response["result"], json!({}));
}

#[tokio::test]
async fn tools_list_returns_all_five_tools() {
    let app = app();
    let response = mcp_call(
        &app,
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    )
    .await;
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 2);
    let tools = response["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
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
    for tool in tools {
        assert!(tool["description"].is_string());
        assert_eq!(tool["inputSchema"]["type"], "object");
    }
    let launch = tools
        .iter()
        .find(|tool| tool["name"] == "mercury_launch_mission")
        .unwrap();
    let props = &launch["inputSchema"]["properties"];
    assert!(props["target_id"].is_object());
    assert!(props["goal"].is_object());
    assert!(props["budget_avax"].is_object());
}

#[tokio::test]
async fn tools_call_list_agents_returns_specialists() {
    let app = app();
    let response = mcp_call(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "mercury_list_agents", "arguments": {} }
        }),
    )
    .await;
    let payload = tool_payload(&response);
    let agents = payload["agents"].as_array().unwrap();
    assert_eq!(agents.len(), 3);
    for agent in agents {
        assert!(agent["address"].as_str().unwrap().starts_with("0x"));
        assert!(agent["role"].is_string());
        assert!(agent["snowtraceUrl"]
            .as_str()
            .unwrap()
            .starts_with("https://testnet.snowtrace.io/address/0x"));
    }
}

#[tokio::test]
async fn tools_call_get_contracts_returns_four_live_fuji_contracts() {
    let app = app();
    let response = mcp_call(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "mercury_get_contracts" }
        }),
    )
    .await;
    let payload = tool_payload(&response);
    assert_eq!(payload["chainId"], 43113);
    assert_eq!(payload["network"], "Avalanche Fuji");
    let contracts = payload["contracts"].as_array().unwrap();
    assert_eq!(contracts.len(), 4);
    let addresses: Vec<&str> = contracts
        .iter()
        .map(|c| c["address"].as_str().unwrap())
        .rev()
        .collect();
    assert_eq!(
        addresses,
        [
            "0x6555962A703471eDc170a7b4537F4BCb2907c775",
            "0x67D216A7Df3B4f05dD637ca0A484d5AE9B900e37",
            "0xa40Eba23edafa19122d79A25C8b655D82d3AFA33",
            "0xA1dB47907A7266a35dDae48f6d9d3095e75A18b6",
        ]
    );
    for contract in contracts {
        let address = contract["address"].as_str().unwrap();
        assert_eq!(
            contract["snowtraceUrl"],
            format!("https://testnet.snowtrace.io/address/{address}")
        );
        assert_eq!(contract["healthy"], true);
    }
    assert_eq!(payload["health"]["ok"], true);
    assert!(payload["health"]["rpcReachable"].is_boolean());
    assert!(payload["health"]["forgeAvailable"].is_boolean());
    assert_eq!(payload["health"]["chainIdOk"], true);
}

#[tokio::test]
async fn tools_call_get_metrics_returns_protocol_schema() {
    let app = app();
    let response = mcp_call(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": { "name": "mercury_get_metrics", "arguments": {} }
        }),
    )
    .await;
    let payload = tool_payload(&response);
    assert!(payload["total_missions"].is_u64());
    assert!(payload["mode_a_missions"].is_u64());
    assert!(payload["mode_b_missions"].is_u64());
    assert!(payload["completed_missions"].is_u64());
    assert_eq!(payload["active_agents"], 3);
    assert!(payload["total_escrow_avax"].is_string());
    assert_eq!(payload["chain_id"], 43113);
    assert!(payload["forge_available"].is_boolean());
}

#[tokio::test]
async fn tools_call_launch_mission_mode_b_and_get_mission() {
    let app = app();
    let launched = mcp_call(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "mercury_launch_mission",
                "arguments": { "goal": "Build a vault", "budget_avax": "0.1" }
            }
        }),
    )
    .await;
    let payload = tool_payload(&launched);
    assert_eq!(payload["mode"], "mission");
    assert_eq!(payload["status"], "accepted");
    assert_eq!(payload["budget_avax"], "0.1");
    let mission_id = payload["mission_id"].as_str().unwrap();

    let mission = timeout(Duration::from_secs(30), async {
        loop {
            let response = mcp_call(
                &app,
                json!({
                    "jsonrpc": "2.0",
                    "id": 7,
                    "method": "tools/call",
                    "params": { "name": "mercury_get_mission", "arguments": { "mission_id": mission_id } }
                }),
            )
            .await;
            let mission = tool_payload(&response);
            let status = mission["status"].as_str().unwrap_or_default();
            if status != "running" && status != "created" {
                break mission;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("mission did not settle in time");
    assert_eq!(mission["id"], mission_id);
    assert_eq!(mission["status"], "settled");
}

#[tokio::test]
async fn tools_call_reports_validation_errors_as_tool_errors() {
    let app = app();
    let bad_target = mcp_call(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 8,
            "method": "tools/call",
            "params": { "name": "mercury_launch_mission", "arguments": { "target_id": "nope" } }
        }),
    )
    .await;
    assert_eq!(bad_target["result"]["isError"], true);

    let unknown_mission = mcp_call(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 9,
            "method": "tools/call",
            "params": { "name": "mercury_get_mission", "arguments": { "mission_id": "m_999" } }
        }),
    )
    .await;
    assert_eq!(unknown_mission["result"]["isError"], true);

    let unknown_method = mcp_call(
        &app,
        json!({ "jsonrpc": "2.0", "id": 10, "method": "does/not/exist" }),
    )
    .await;
    assert_eq!(unknown_method["error"]["code"], -32601);
}
