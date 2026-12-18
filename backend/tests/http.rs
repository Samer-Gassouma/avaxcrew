use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use mercury::{
    api,
    config::{
        Config, DEFAULT_DEVELOPER_ADDRESS, DEFAULT_RESEARCHER_ADDRESS, DEFAULT_VERIFIER_ADDRESS,
    },
    relayer::Relayer,
};
use serde_json::{Value, json};
use tokio::time::{Duration, sleep, timeout};
use tower::ServiceExt;
fn app() -> Router {
    let mut config = Config::load();
    config.force_simulated = true;
    config.bid_delay_ms = 2;
    api::router(Relayer(config))
}
async fn call(app: &Router, path: &str, body: Option<Value>) -> Value {
    let (request, status) = match body {
        Some(v) => (
            Request::post(path)
                .header("content-type", "application/json")
                .body(Body::from(v.to_string())),
            202,
        ),
        None => (Request::get(path).body(Body::empty()), 200),
    };
    let response = app.clone().oneshot(request.unwrap()).await.unwrap();
    assert_eq!(response.status(), status);
    serde_json::from_slice(&to_bytes(response.into_body(), 100000).await.unwrap()).unwrap()
}
/// Polls mission detail until the mission reaches a terminal state.
async fn wait_for_settled(app: &Router, id: &str) -> Value {
    let mission = timeout(Duration::from_secs(5), async {
        loop {
            let m = call(app, &format!("/api/missions/{id}"), None).await;
            if m["status"] == "settled" || m["status"] == "error" {
                break m;
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(mission["status"], "settled", "mission ended in error: {mission}");
    mission
}
#[tokio::test]
async fn health() {
    assert_eq!(call(&app(), "/health", None).await["ok"], true)
}
#[tokio::test]
async fn agents() {
    assert_eq!(
        call(&app(), "/api/agents", None).await["agents"]
            .as_array()
            .unwrap()
            .len(),
        3
    )
}
#[tokio::test]
async fn agents_expose_reputation() {
    let response = call(&app(), "/api/agents", None).await;
    let agents = response["agents"].as_array().unwrap();
    let mut scores = vec![];
    for agent in agents {
        assert_eq!(agent["active"], true);
        let score = agent["reputationScore"].as_u64().unwrap();
        assert!(score <= 1000, "reputationScore within 0..=1000, got {score}");
        scores.push(score);
    }
    let mut sorted = scores.clone();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    assert_eq!(scores, sorted, "agents sorted by reputation desc");
}
#[tokio::test]
async fn settlement_and_ledger() {
    let app = app();
    let response = call(
        &app,
        "/api/missions",
        Some(json!({"mode":"mission","prompt":"Build a vault","budgetAvax":"0.1"})),
    )
    .await;
    let id = response["missionId"].as_str().unwrap();
    let mission = wait_for_settled(&app, id).await;
    assert_eq!(mission["deliverables"].as_array().unwrap().len(), 3);
    let ledger = call(&app, "/api/ledger", None).await;
    assert_eq!(ledger["ledger"].as_array().unwrap().len(), 3);
    assert_eq!(ledger["ledger"][0]["missionId"], id);
}
/// Mode A: audit -> patch -> verify -> settle. Two tasks (audit + remediate),
/// each verified and settled into the simulated escrow ledger.
#[tokio::test]
async fn mode_a_audit_mission_lifecycle() {
    let app = app();
    let response = call(
        &app,
        "/api/missions",
        Some(json!({
            "mode": "audit",
            "prompt": "Audit AccessControlVault for missing access-control checks and patch them",
            "budgetAvax": "0.2",
            "targetId": "access-control-vault",
        })),
    )
    .await;
    let id = response["missionId"].as_str().unwrap().to_string();
    assert_eq!(response["wsUrl"], "/ws");
    let mission = wait_for_settled(&app, &id).await;
    assert_eq!(mission["mode"], "audit");
    assert_eq!(mission["phase"], "completed");
    assert_eq!(mission["targetId"], "access-control-vault");
    let tasks = mission["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2, "Mode A plans audit + remediate");
    assert_eq!(tasks[0]["kind"], "audit");
    assert_eq!(tasks[1]["kind"], "remediate");
    assert!(tasks.iter().all(|t| t["status"] == "Completed"));
    assert_eq!(
        tasks[0]["specialist"].as_str().unwrap().to_lowercase(),
        DEFAULT_RESEARCHER_ADDRESS.to_lowercase(),
        "audit task assigned to researcher"
    );
    assert_eq!(
        tasks[1]["specialist"].as_str().unwrap().to_lowercase(),
        DEFAULT_DEVELOPER_ADDRESS.to_lowercase(),
        "remediate task assigned to developer"
    );
    assert!(tasks.iter().all(|t| t["priceAvax"] == "0.1"));
    let deliverables = mission["deliverables"].as_array().unwrap();
    assert_eq!(deliverables.len(), 2);
    assert!(deliverables[0]["content"].as_str().unwrap().contains("Review privileged calls"));
    assert!(deliverables[1]["content"].as_str().unwrap().contains("Guard privileged calls"));
    assert!(deliverables
        .iter()
        .all(|d| d["deliverableHash"].as_str().unwrap().starts_with("0x")));
    assert_eq!(mission["result"]["spentAvax"], "0.2");
    assert_eq!(mission["result"]["refundedAvax"], "0");
    assert_eq!(mission["simulated"], true);
    let entries = mission["ledger"].as_array().unwrap();
    assert_eq!(entries.len(), 2, "one settlement per task");
    assert!(entries.iter().all(|e| e["step"] == "task.settled"));
    assert!(entries.iter().all(|e| e["blockNumber"].is_null()));
    assert!(entries.iter().all(|e| e["txHash"].as_str().unwrap().starts_with("0x")));
    let ledger = call(&app, "/api/ledger", None).await;
    let entries = ledger["ledger"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|e| e["missionId"] == id));
    assert!(entries.iter().all(|e| e["simulated"] == true));
}
/// Mode B: research -> build -> verify. Three tasks settled through the same
/// escrow flow as Mode A.
#[tokio::test]
async fn mode_b_universal_mission_lifecycle() {
    let app = app();
    let response = call(
        &app,
        "/api/missions",
        Some(json!({"mode":"mission","prompt":"Build a landing page for an AI startup","budgetAvax":"0.3"})),
    )
    .await;
    let id = response["missionId"].as_str().unwrap().to_string();
    let mission = wait_for_settled(&app, &id).await;
    assert_eq!(mission["mode"], "mission");
    assert_eq!(mission["phase"], "completed");
    let tasks = mission["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 3, "Mode B plans research + develop + verify");
    assert_eq!(tasks[0]["kind"], "research");
    assert_eq!(tasks[1]["kind"], "develop");
    assert_eq!(tasks[2]["kind"], "verify");
    assert!(tasks.iter().all(|t| t["status"] == "Completed"));
    assert_eq!(
        tasks[2]["specialist"].as_str().unwrap().to_lowercase(),
        DEFAULT_VERIFIER_ADDRESS.to_lowercase(),
        "verify task assigned to verifier"
    );
    let deliverables = mission["deliverables"].as_array().unwrap();
    assert_eq!(deliverables.len(), 3);
    assert!(deliverables[0]["content"].as_str().unwrap().contains("Identify inputs"));
    assert!(deliverables[2]["content"].as_str().unwrap().contains("exercise invalid inputs"));
    assert_eq!(mission["result"]["spentAvax"], "0.3");
    assert_eq!(mission["result"]["refundedAvax"], "0");
    assert_eq!(mission["ledger"].as_array().unwrap().len(), 3);
    let ledger = call(&app, "/api/ledger", None).await;
    let entries = ledger["ledger"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    assert!(entries
        .iter()
        .all(|e| e["missionId"] == id && e["step"] == "task.settled"));
    let list = call(&app, "/api/missions", None).await;
    let missions = list["missions"].as_array().unwrap();
    assert_eq!(missions.len(), 1);
    assert_eq!(missions[0]["id"], id);
    assert_eq!(missions[0]["status"], "settled");
}
